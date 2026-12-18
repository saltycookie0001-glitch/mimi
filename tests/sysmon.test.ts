import { expect, test } from "bun:test";
import { chartPoints, fmtMem, fmtRate, push, SAMPLES } from "../src/sysmon-util";

const en = { kbs: "KB/s", mbs: "MB/s", gb: "GB" }, ru = { kbs: "КБ/с", mbs: "МБ/с", gb: "ГБ" };

test("rates use KB/s below 1 MB/s and MB/s above", () => {
  expect(fmtRate(0, en)).toBe("0 KB/s");
  expect(fmtRate(512 * 1024, en)).toBe("512 KB/s");
  expect(fmtRate(1024 * 1024 - 1, en)).toBe("1,024 KB/s");
  expect(fmtRate(1.5 * 1048576, en)).toBe("1.5 MB/s");
  expect(fmtRate(-5, en)).toBe("0 KB/s");
  expect(fmtRate(2.5 * 1048576, ru, "ru-RU")).toBe("2,5 МБ/с");
});

test("memory shows used and total in GB", () => {
  expect(fmtMem(11.2 * 1073741824, 31.8 * 1073741824, en)).toBe("11.2 / 31.8 GB");
});

test("the chart keeps the last 60 samples and puts the newest at the right edge", () => {
  let s: number[] = [];
  for (let i = 0; i < 70; i++) s = push(s, i);
  expect(s.length).toBe(SAMPLES);
  expect(s[0]).toBe(10);
  const pts = chartPoints([0, 100]).split(" ");
  expect(pts[1]).toBe("240.0,2.0"); // 100 % at the top, right edge
  expect(pts[0].startsWith("235.9")).toBe(true); // 0 % at the bottom, one step left
  expect(pts[0].endsWith(",62.0")).toBe(true);
  expect(chartPoints([])).toBe("");
  expect(chartPoints([150]).endsWith(",2.0")).toBe(true); // capped
});
