import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { PROVIDERS, STEPS_H, PICK_H, ago, canOpen, daysAhead, noteKey, stepKeys } from "../src/callink-util";
import { en } from "../src/i18n/en";

const E = en as Record<string, string>;

test("every provider has 3 steps that exist in English; work Outlook shares Outlook's", () => {
  expect(PROVIDERS.map((p) => p.key)).toEqual(["google", "outlook", "outlook_work", "icloud", "fastmail", "proton", "other"]);
  for (const p of PROVIDERS) {
    expect(stepKeys(p.key)).toHaveLength(3);
    for (const k of stepKeys(p.key)) expect(k in E).toBe(true);
    if (p.labelKey) expect(p.labelKey in E).toBe(true);
    else expect(p.label).toBeTruthy();
  }
  expect(stepKeys("outlook_work")).toEqual(stepKeys("outlook"));
});

test("notes: Outlook, work, iCloud and Proton only", () => {
  expect(PROVIDERS.filter((p) => noteKey(p.key)).map((p) => p.key)).toEqual(["outlook", "outlook_work", "icloud", "proton"]);
  expect(E[noteKey("outlook_work")!]).toContain("admin");
  expect(E[noteKey("proton")!]).toContain("8 hours");
  expect(E[noteKey("icloud")!]).toContain("public");
});

test("only Other has no settings page", () => {
  expect(PROVIDERS.filter((p) => !canOpen(p.key)).map((p) => p.key)).toEqual(["other"]);
});

test("the dialog fits the 376 px panel", () => {
  expect(PICK_H).toBeLessThanOrEqual(376);
  expect(STEPS_H).toBeLessThanOrEqual(376);
});

test("ago", () => {
  const now = 1_000_000_000_000;
  expect(ago(0, now).unit).toBe("never");
  expect(ago(now - 20_000, now).unit).toBe("now");
  expect(ago(now - 5 * 60000, now)).toEqual({ unit: "min", n: 5 });
  expect(ago(now - 3 * 3600000 - 1000, now)).toEqual({ unit: "hour", n: 3 });
  expect(ago(now + 5000, now).unit).toBe("now"); // clock skew
});

test("daysAhead counts local calendar days", () => {
  const now = new Date(2026, 11, 22, 23, 50).getTime();
  expect(daysAhead(new Date(2026, 11, 22, 23, 59).getTime(), now)).toBe(0);
  expect(daysAhead(new Date(2026, 11, 23, 0, 5).getTime(), now)).toBe(1);
  expect(daysAhead(new Date(2026, 11, 24, 9, 0).getTime(), now)).toBe(2);
});

test("the page never takes an address from the dialog markup or sends one except the paste field", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const ts = readFileSync(new URL("../src/callink.ts", import.meta.url), "utf8");
  expect(html).toContain('id="cl-in"');
  expect(ts.match(/invoke[^;]*calink_paste/g)?.length).toBe(1);
  expect(ts).not.toMatch(/console\./);
  expect(ts).not.toMatch(/localStorage|sessionStorage/);
});
